import type { MouseEvent } from "react";
import { isMac } from "@/features/file-manager/key_labels";
import type { FilesPlace } from "@/features/file-manager/model";

export type GoTo = (place: FilesPlace, newTab?: boolean) => void;

type Press = Pick<MouseEvent, "button" | "metaKey" | "ctrlKey">;

/** Whether a press asks for a new tab: the middle button, or ⌘ (Ctrl elsewhere) held. */
export const wantsNewTab = (event: Press) =>
  event.button === 1 || (isMac ? event.metaKey : event.ctrlKey);

/** What a row that opens a place listens for. */
export const goPress = (place: FilesPlace, onGo: GoTo) => ({
  onClick: (event: MouseEvent) => onGo(place, wantsNewTab(event)),
  onAuxClick: (event: MouseEvent) => {
    if (event.button === 1) onGo(place, true);
  },
});
