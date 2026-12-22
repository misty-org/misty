import type { BuddyCaptionState, BuddyProactiveCardItem, UserStroke } from "@misty/ui";
import { invoke } from "@/native/invoke";
import type { BuddySnapshot } from "./buddy_controls";

export interface BuddyHotkeyConfig {
  buddyShortcut: string;
  dictationShortcut: string;
  enabled: boolean;
}

export type BuddyTtsProvider = "local" | "openai" | "eleven_labs" | "gemini";

export interface BuddyTtsConfig {
  provider: BuddyTtsProvider;
  voice: string;
  rate: number;
  captionsEnabled: boolean;
  bargeInEnabled: boolean;
}

export interface BuddyTtsState {
  config: BuddyTtsConfig;
  keys: {
    openai: boolean;
    elevenlabs: boolean;
    gemini: boolean;
    localBinary: string | null;
  };
}

export interface BuddyNotchGeometry {
  hasNotch: boolean;
  displayX: number;
  displayY: number;
  displayWidth: number;
  displayHeight: number;
  safeTop: number;
  notchWidth: number;
}

export interface Scene3dObject {
  id: string;
  label: string;
  description?: string;
  shape:
    | { type: "box"; size: [number, number, number] }
    | { type: "sphere"; radius: number }
    | { type: "cylinder"; radius_top: number; radius_bottom: number; height: number }
    | { type: "cone"; radius: number; height: number }
    | { type: "torus"; radius: number; tube: number }
    | { type: "plane"; width: number; height: number }
    | { type: "tube"; points: [number, number, number][]; radius: number };
  position: [number, number, number];
  rotation: [number, number, number];
  scale: [number, number, number];
  color: string;
  opacity?: number;
  metalness?: number;
  roughness?: number;
  wireframe?: boolean;
  explodeOffset?: [number, number, number];
  spinY?: number;
}

export interface Scene3dSpec {
  camera: [number, number, number];
  background?: string;
  objects: Scene3dObject[];
  autoRotate?: boolean;
  explodeEnabled?: boolean;
}

export type BuddyRichCardPayload =
  | { kind: "diagram"; title: string; mermaid: string; sketch?: boolean; caption?: string }
  | { kind: "image"; title: string; dataUrl: string; caption?: string }
  | { kind: "scene3d"; title: string; spec: Scene3dSpec; caption?: string };

export interface BuddyRichCardSnapshot {
  visible: boolean;
  payload: BuddyRichCardPayload | null;
}

export interface BuddyProactiveSources {
  connectedApps: boolean;
  tasksWorkspaces: boolean;
  webSearch: boolean;
}

export interface BuddyConnectorAccountSlot {
  id: string;
  provider: string;
  label: string;
  enabled: boolean;
}

export interface BuddyRoutine {
  id: string;
  name: string;
  dayRule: string;
  hour: number;
  minute: number;
  prompt: string;
  accountSlotId?: string | null;
  enabled: boolean;
  lastFiredDay?: string | null;
}

export interface BuddyProactiveSnapshot {
  morningScanEnabled: boolean;
  morningHour: number;
  sources: BuddyProactiveSources;
  accountSlots: BuddyConnectorAccountSlot[];
  cards: BuddyProactiveCardItem[];
  routines: BuddyRoutine[];
}

export interface BuddyBrowserBridgeStatus {
  running: boolean;
  port: number;
  endpoint: string;
  tokenPreview: string;
  connectedTabUrl: string | null;
  connectedTabTitle: string | null;
}

export interface BuddyDictationEvent {
  active: boolean;
  transcribing: boolean;
  lastText: string;
  error: string;
}

export type { BuddyCaptionState };

export const buddyAPI = {
  hotkeysGet: () => invoke<BuddyHotkeyConfig>("buddy_hotkeys_get"),
  hotkeysSet: (config: BuddyHotkeyConfig) =>
    invoke<BuddyHotkeyConfig>("buddy_hotkeys_set", { config }),

  ttsGet: () => invoke<BuddyTtsState>("buddy_tts_get"),
  ttsSet: (config: BuddyTtsConfig) =>
    invoke<BuddyTtsConfig>("buddy_tts_set", { config }),
  ttsSetKey: (provider: "openai" | "elevenlabs" | "gemini", key: string) =>
    invoke<BuddyTtsState["keys"]>("buddy_tts_set_key", { provider, key }),

  notchGeometry: () => invoke<BuddyNotchGeometry>("buddy_notch_geometry"),

  cardSnapshot: () => invoke<BuddyRichCardSnapshot>("buddy_card_snapshot"),
  cardDismiss: () => invoke<void>("buddy_card_dismiss"),
  cardAskPart: (partLabel: string, description?: string) =>
    invoke<BuddySnapshot>("buddy_card_ask_part", { partLabel, description }),
  cardShowDemo: (kind: "diagram" | "image" | "scene3d") =>
    invoke<string>("buddy_card_show_demo", { kind }),
  testMath: () => invoke<string>("buddy_test_math"),

  proactiveSnapshot: () => invoke<BuddyProactiveSnapshot>("buddy_proactive_snapshot"),
  proactiveUpdate: (patch: {
    morningScanEnabled?: boolean;
    morningHour?: number;
    sources?: BuddyProactiveSources;
  }) => invoke<BuddyProactiveSnapshot>("buddy_proactive_update", patch),
  proactiveScan: () => invoke<BuddyProactiveSnapshot>("buddy_proactive_scan"),
  proactiveConfirm: (id: string) =>
    invoke<BuddySnapshot>("buddy_proactive_confirm", { id }),
  proactiveDismiss: (id: string) =>
    invoke<BuddyProactiveSnapshot>("buddy_proactive_dismiss", { id }),

  accountUpsert: (slot: BuddyConnectorAccountSlot) =>
    invoke<BuddyProactiveSnapshot>("buddy_account_upsert", { slot }),
  accountRemove: (id: string) =>
    invoke<BuddyProactiveSnapshot>("buddy_account_remove", { id }),

  routineUpsert: (routine: BuddyRoutine) =>
    invoke<BuddyProactiveSnapshot>("buddy_routine_upsert", { routine }),
  routineRemove: (id: string) =>
    invoke<BuddyProactiveSnapshot>("buddy_routine_remove", { id }),

  bridgeStatus: () => invoke<BuddyBrowserBridgeStatus>("buddy_bridge_status"),
  bridgeStart: () => invoke<BuddyBrowserBridgeStatus>("buddy_bridge_start"),
  bridgeToken: () => invoke<string>("buddy_bridge_token"),
  bridgeRotate: () => invoke<BuddyBrowserBridgeStatus>("buddy_bridge_rotate"),

  setDrawMode: (active: boolean) =>
    invoke<boolean>("buddy_draw_mode", { active }),
  submitDrawing: (strokes: UserStroke[], prompt?: string) =>
    invoke<BuddySnapshot>("buddy_submit_drawing", {
      strokes,
      prompt: prompt ?? null,
    }),
};
