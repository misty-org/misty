// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong) and
// Freefall (MIT, Copyright (c) 2026 Walid Boulanouar).
import type {
  CompanionMood,
  BuddyEngineChoice,
  BuddyTurnTimings,
  BuddyConfirmationRequest,
  BuddyMode,
  ScreenAnnotationItem,
  SixClocksMetrics,
} from "@misty/ui";
import { invoke } from "@/native/invoke";

import type { BuddyPermissions } from "@/native/ipc/buddy";
export {
  buddyPermissionsAPI,
  type BuddyPermissionKind,
  type BuddyPermissions,
  type MicrophonePermissionState,
  type ScreenRecordingCheck,
} from "@/native/ipc/buddy";

export interface SixClocksEntry {
  timestampMs: number;
  prompt: string;
  mode: string;
  route: string;
  engineId: string | null;
  outcome: string;
  clocks: SixClocksMetrics;
}

export interface BuddySnapshot {
  visible: boolean;
  busy: boolean;
  listening: boolean;
  status: string;
  answer: string;
  error: string;
  activeTool: string | null;
  companionMood: CompanionMood;
  lastRoute: "local" | "engine" | null;
  lastLatencyMs: number | null;
  timings: BuddyTurnTimings | null;
  lastClocks: SixClocksMetrics | null;
  recentClocks: SixClocksEntry[];
  pendingConfirmation: BuddyConfirmationRequest | null;
  engineId: string;
  availableEngines: BuddyEngineChoice[];
  mode: BuddyMode;
  driveConsent: boolean;
  privateMode: boolean;
  speakReplies: boolean;
  voiceAvailable: boolean;
  permissions: BuddyPermissions;
}

export interface BuddyConfigPatch {
  engineId?: string;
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
  setConfig: (patch: BuddyConfigPatch) =>
    invoke<BuddySnapshot>("buddy_bar_set_config", { patch }),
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
