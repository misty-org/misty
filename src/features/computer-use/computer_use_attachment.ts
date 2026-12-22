// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong) and
// Freefall (MIT, Copyright (c) 2026 Walid Boulanouar).
import type {
  CompanionMood,
  CopilotEngineChoice,
  CopilotTurnTimings,
  FreefallConfirmationRequest,
  FreefallMode,
  ScreenAnnotationItem,
  SixClocksMetrics,
} from "@misty/ui";
import { invoke } from "@/native/invoke";

import type { ComputerUsePermissions } from "@/native/ipc/computer_use";
export {
  computerUseAPI,
  type ComputerUseAppIdentity,
  type ComputerUsePermissionKind,
  type ComputerUsePermissions,
  type MicrophonePermissionState,
  type ScreenRecordingCheck,
} from "@/native/ipc/computer_use";

const attached = new Set<string>();
const draftKey = "draft";

export function takeComputerUseAttachment(conversationId: string): boolean {
  const used = attached.has(conversationId) || attached.has(draftKey);
  attached.delete(conversationId);
  attached.delete(draftKey);
  return used;
}

export interface SixClocksEntry {
  timestampMs: number;
  prompt: string;
  mode: string;
  route: string;
  engineId: string | null;
  outcome: string;
  clocks: SixClocksMetrics;
}

export interface DesktopCopilotSnapshot {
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
  timings: CopilotTurnTimings | null;
  lastClocks: SixClocksMetrics | null;
  recentClocks: SixClocksEntry[];
  pendingConfirmation: FreefallConfirmationRequest | null;
  engineId: string;
  availableEngines: CopilotEngineChoice[];
  mode: FreefallMode;
  driveConsent: boolean;
  privateMode: boolean;
  speakReplies: boolean;
  voiceAvailable: boolean;
  permissions: ComputerUsePermissions;
}

export interface DesktopCopilotConfigPatch {
  engineId?: string;
  mode?: FreefallMode;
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

export const desktopCopilotAPI = {
  state: () => invoke<DesktopCopilotSnapshot>("computer_use_copilot_state"),
  toggle: () => invoke<DesktopCopilotSnapshot>("computer_use_copilot_toggle"),
  hide: () => invoke<DesktopCopilotSnapshot>("computer_use_copilot_hide"),
  setConfig: (patch: DesktopCopilotConfigPatch) =>
    invoke<DesktopCopilotSnapshot>("computer_use_copilot_set_config", { patch }),
  run: (prompt: string) => invoke<DesktopCopilotSnapshot>("computer_use_copilot_run", { prompt }),
  confirm: (id: string, approve: boolean) =>
    invoke<DesktopCopilotSnapshot>("computer_use_copilot_confirm", { id, approve }),
  escape: () => invoke<DesktopCopilotSnapshot>("computer_use_copilot_escape"),
  stop: () => invoke<DesktopCopilotSnapshot>("computer_use_copilot_stop"),
  clearAnnotations: () => invoke<DesktopCopilotSnapshot>("computer_use_copilot_clear_annotations"),
  resize: (height: number) => invoke<void>("computer_use_copilot_resize", { height }),
  voiceStart: () => invoke<DesktopCopilotSnapshot>("computer_use_copilot_voice_start"),
  voiceStop: () => invoke<DesktopCopilotSnapshot>("computer_use_copilot_voice_stop"),
  annotationsSnapshot: () => invoke<ScreenAnnotationsSnapshot>("computer_use_annotations_snapshot"),
};

export const whisperServerAPI = {
  status: (probe = false) => invoke<WhisperServerStatus>("voice_whisper_server_status", { probe }),
  configure: (patch: Partial<WhisperServerConfig>) =>
    invoke<WhisperServerStatus>("voice_whisper_server_configure", { patch }),
};
