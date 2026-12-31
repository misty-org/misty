import { voicePath } from "@/shared/lib/voicePath";
import { create } from "zustand";
import type { PipCorner } from "@misty-ui/desktop";
import type { ActiveCall } from "@misty/work/calls/callStore";
import type { CallControls } from "@misty/work/calls/callTypes";

export type CallFace = { avatar_version?: number; avatar_decoration?: unknown };

export interface CallWhere {
  kind: "people";
  title: string;
  live: boolean;
  canShow: boolean;
  voiceSpaceId?: string;
  open(): void;
  isHome(at: { pathname: string; search: string }): boolean;
}

interface CallSessionState {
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

export function callPath(call: ActiveCall): string {
  return call.place.chatPath || voicePath(call.place.spaceId, call.place.channelId);
}
