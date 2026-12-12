import { spaceIcons, type LibraryCreateItem } from "@misty/ui";
import { warmLibraryKind } from "@/features/spaces/library/library_warmup";
import { roomKinds, type RoomKind } from "@/features/spaces/rooms/room_kinds";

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

export function libraryStarters(newDocument: (kind: RoomKind) => unknown, ask: () => void) {
  return [
    { label: "Write a document", icon: spaceIcons.docs, onClick: () => void newDocument("docs") },
    {
      label: "Make a presentation",
      icon: roomKinds.slides.icon,
      onClick: () => void newDocument("slides"),
    },
    {
      label: "Start a sheet",
      icon: roomKinds.sheets.icon,
      onClick: () => void newDocument("sheets"),
    },
    {
      label: "Start a canvas",
      icon: roomKinds.canvas.icon,
      onClick: () => void newDocument("canvas"),
    },
    {
      label: "Start a whiteboard",
      icon: roomKinds.whiteboard.icon,
      onClick: () => void newDocument("whiteboard"),
    },
    { label: "Ask an agent to make something", icon: spaceIcons.chat, onClick: ask },
  ];
}
