import { type LibraryCreateItem } from "@misty/ui";
import { warmLibraryKind } from "@/features/spaces/library/library_warmup";
import { type RoomKind } from "@/features/spaces/rooms/room_kinds";

const createKinds = [
  ["docs", "Docs"],
  ["slides", "Slides"],
  ["sheets", "Sheets"],
  ["canvas", "Canvas"],
  ["whiteboard", "Whiteboard"],
] as const;

export function libraryCreateItems(
  making: boolean,
  newDocument: (kind: RoomKind) => unknown,
): LibraryCreateItem[] {
  return createKinds.map(([kind, label]) => ({
    kind,
    label,
    disabled: making,
    onCreate: () => void newDocument(kind),
    onPrepare: () => void warmLibraryKind(kind),
  }));
}
