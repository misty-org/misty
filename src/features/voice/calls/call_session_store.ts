import { create } from "zustand";
import type { PipCorner } from "@misty/ui";
import type { ActiveCall } from "./call_store";
import type { CallControls } from "./use_live_kit_call";

export type CallFace = { avatar_version?: number; avatar_decoration?: unknown };

export interface CallWhere {
  kind: "people";
  title: string;
  live: boolean;
  canShow: boolean;
  voiceSpaceId?: string;
  voiceChannelId?: string;
  open(): void;
  isHome(at: { pathname: string; search: string }): boolean;
}

export interface CallOrchestrator {
  name: string;
  joined: boolean;
  speaking: boolean;
  status: string;
  talking: boolean;
  join(): void;
  leave(): void;
  talk(): void;
}

interface CallSessionState {
  orchestrator: CallOrchestrator | null;
  where: CallWhere | null;
  controls: CallControls | null;
  nameOf: (userId: string) => string;
  faceOf: (userId: string) => CallFace | undefined;
  fullscreen: boolean;
  pinned: string | null;
  pipCorner: PipCorner;
  devicesOpen: "audio" | "sound" | "camera" | null;
  screenZoom: number;
  setScreenZoom(zoom: number): void;
  setDevicesOpen(which: "audio" | "sound" | "camera" | null): void;
  publish(session: Pick<CallSessionState, "where" | "controls" | "nameOf" | "faceOf">): void;
  clear(): void;
  setFullscreen(on: boolean): void;
  pin(personId: string | null): void;
  setPipCorner(corner: PipCorner): void;
}

export const useCallSession = create<CallSessionState>((set) => ({
  orchestrator: null,
  where: null,
  controls: null,
  nameOf: (userId) => userId,
  faceOf: () => undefined,
  fullscreen: false,
  pinned: null,
  pipCorner: "bottom-right",
  devicesOpen: null,
  screenZoom: 1,
  setScreenZoom: (screenZoom) => set({ screenZoom }),
  setDevicesOpen: (devicesOpen) => set({ devicesOpen }),
  publish: (session) => set(session),
  clear: () =>
    set({
      orchestrator: null,
      where: null,
      controls: null,
      fullscreen: false,
      pinned: null,
      devicesOpen: null,
      screenZoom: 1,
    }),
  setFullscreen: (fullscreen) => set({ fullscreen }),
  pin: (pinned) => set({ pinned }),
  setPipCorner: (pipCorner) => set({ pipCorner }),
}));

export const voicePath = (spaceId: string, channelId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/voice/${encodeURIComponent(channelId)}`;

export function callPath(call: ActiveCall): string {
  return voicePath(call.place.spaceId, call.place.channelId);
}
