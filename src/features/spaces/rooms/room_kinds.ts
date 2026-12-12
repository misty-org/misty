import { Blocks, FileText, PenTool, Presentation, Sheet, type LucideIcon } from "lucide-react";

export type RoomKind = "docs" | "slides" | "sheets" | "canvas" | "whiteboard";

export interface RoomKindInfo {
  kind: RoomKind;
  name: string;
  noun: string;
  extension: string;
  mime: string;
  icon: LucideIcon;
  starter: string;
  opens(name: string): boolean;
}

export const roomKinds: Record<RoomKind, RoomKindInfo> = {
  docs: {
    kind: "docs",
    name: "Docs",
    noun: "document",
    extension: "docx",
    mime: "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    icon: FileText,
    starter: "",
    opens: (name) => /\.(docx|odt|rtf)$/i.test(name),
  },
  slides: {
    kind: "slides",
    name: "Slides",
    noun: "presentation",
    extension: "pptx",
    mime: "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    icon: Presentation,
    starter: "",
    opens: (name) => /\.(pptx|ppsx|potx)$/i.test(name),
  },
  sheets: {
    kind: "sheets",
    name: "Sheets",
    noun: "sheet",
    extension: "xlsx",
    mime: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    icon: Sheet,
    starter: "",
    opens: (name) => /\.(xlsx|xlsm|ods|csv|tsv)$/i.test(name),
  },
  canvas: {
    kind: "canvas",
    name: "Canvas",
    noun: "canvas",
    extension: "canvas",
    mime: "application/json",
    icon: Blocks,
    starter: `${JSON.stringify({ format: "misty-canvas", version: 1, state: "" }, null, 2)}\n`,
    opens: (name) => /\.canvas$/i.test(name),
  },
  whiteboard: {
    kind: "whiteboard",
    name: "Whiteboard",
    noun: "whiteboard",
    extension: "excalidraw",
    mime: "application/vnd.excalidraw+json",
    icon: PenTool,
    starter: `${JSON.stringify({ type: "excalidraw", version: 2, source: "misty", elements: [], appState: {}, files: {} }, null, 2)}\n`,
    opens: (name) => /\.(excalidraw|board|whiteboard)$/i.test(name),
  },
};

export function roomOf(artifact: { name: string }): RoomKind | null {
  for (const info of Object.values(roomKinds)) if (info.opens(artifact.name)) return info.kind;
  return null;
}

export const roomPath = (spaceId: string, kind: RoomKind, artifactId: string) =>
  `/spaces/${encodeURIComponent(spaceId)}/${kind}/${encodeURIComponent(artifactId)}`;

export const isRoomKind = (value: string | null | undefined): value is RoomKind =>
  value === "docs" ||
  value === "slides" ||
  value === "sheets" ||
  value === "canvas" ||
  value === "whiteboard";
